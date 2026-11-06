FROM python:3.13-slim
RUN apt-get update && apt-get install -y --no-install-recommends iputils-ping snmp && rm -rf /var/lib/apt/lists/*
COPY panel /app
WORKDIR /app
ENV DATOS=/datos PYTHONUNBUFFERED=1
EXPOSE 8095
CMD ["python3", "/app/servidor.py"]
